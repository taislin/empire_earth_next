//! `extern "C"` for the civilization builder whole (`civ_whole.rs`, `civ_edit.rs`, `civ_list.rs`): its entry
//! points (the game's open paths, the timer, the blinking button, the campaign's save, the edited civilization's
//! end, the questions' answers), the list box's overrides (`EECBUIListBox`'s forwarders), and the one host
//! (`civ_host.rs`, over the C++ shims of `Civilization Builder/EECivilizationBuilder.cpp`).
#![allow(clippy::missing_safety_doc)]

use core::ffi::c_void;

use crate::screens::civ_builder_model::{form_op, FormOp};
use crate::screens::civ_whole::{self, CbHost, EeScreensCbOut};

/// The host: its ops in Rust (`civ_host.rs`) over the one-statement C++ shims.
pub(crate) struct Host;

impl CbHost for Host {
    fn op(&mut self, op: u32, p: usize, a: i64, b: i64, c: i64, text: &[u8], out: &mut EeScreensCbOut) -> i64 {
        // the builder's forms are model-backed (civ_builder_model.rs): their ops are the model's
        let current = crate::iced_ui::nav_top_form().map(i64::from);
        let model = crate::iced_ui::with_civ_builder(|m| form_op(m, current, op, p, a, b, c, text, out));
        match model {
            Some(FormOp::Answer(r)) => r,
            Some(FormOp::Push(form)) => {
                crate::screens::civ_builder_ffi::push(form);
                0
            }
            Some(FormOp::Fill(form)) => {
                fill_file_list(form);
                0
            }
            Some(FormOp::Delete(form)) => delete_selected_file(form),
            None => crate::screens::civ_host::op(&mut crate::screens::game_cpp::Ffi, op, p, a, b, c, text, out),
        }
    }
}

/// The civilizations' directory (`gStartupDirectory` + `Users\default\Civilizations\`), in the game's form.
fn civilizations_directory() -> Vec<u8> {
    let mut out = EeScreensCbOut::default();
    let op = civ_whole::EE_SCREENS_CBW_STARTUP_DIRECTORY;
    crate::screens::civ_host::op(&mut crate::screens::game_cpp::Ffi, op, 0, 0, 0, 0, &[], &mut out);
    let mut directory = out.text;
    directory.extend_from_slice(b"Users\\default\\Civilizations\\");
    directory
}

/// A game-form path on the native file system.
fn native(path: &[u8]) -> Option<std::path::PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        let bytes = ee_base::plat_core::path::resolve_path(path)?;
        Some(std::path::PathBuf::from(std::ffi::OsString::from_vec(bytes)))
    }
    #[cfg(windows)]
    {
        Some(std::path::PathBuf::from(String::from_utf8_lossy(path).into_owned()))
    }
}

/// `UIFileListBox::CreateEntries(1)` on the dialog `form`'s file list: the civilization files listed, sorted.
fn fill_file_list(form: i64) {
    let mut names = Vec::new();
    if let Some(entries) = native(&civilizations_directory()).and_then(|d| std::fs::read_dir(d).ok()) {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|t| t.is_file()) {
                names.push(entry.file_name().to_string_lossy().into_owned().into_bytes());
            }
        }
    }
    let lines = crate::screens::civ_builder_model::civilization_file_lines(names);
    crate::iced_ui::with_civ_builder(|m| {
        let control = if form == civ_whole::FORM_SAVE { civ_whole::CTL_SAVE_LIST } else { civ_whole::CTL_LOAD_LIST };
        if let Some(list) = m.file_list(form, control) {
            list.delete_all();
            list.lines = lines;
            list.scroll = 0;
        }
    });
}

/// `UIFileListBox::DeleteSelectedFile` on the dialog `form`'s file list: the selected line's file deleted and its
/// line removed -> 0, or the error (no selection, the file not deleted).
fn delete_selected_file(form: i64) -> i64 {
    const ERROR_NOT_ALLOWED: i64 = 0xd;
    const ERROR_FAILED: i64 = 3;
    let control = if form == civ_whole::FORM_SAVE { civ_whole::CTL_SAVE_LIST } else { civ_whole::CTL_LOAD_LIST };
    let selected = crate::iced_ui::with_civ_builder(|m| {
        m.file_list(form, control).and_then(|l| l.current().map(|s| (s, l.lines.get(s as usize).cloned())))
    });
    let Some((index, Some(name))) = selected else { return ERROR_NOT_ALLOWED };
    let mut path = civilizations_directory();
    path.extend_from_slice(&name);
    path.extend_from_slice(b".civ");
    if !native(&path).is_some_and(|p| std::fs::remove_file(p).is_ok()) {
        return ERROR_FAILED;
    }
    crate::iced_ui::with_civ_builder(|m| {
        if let Some(list) = m.file_list(form, control) {
            list.delete(index);
        }
    });
    0
}

/// The civilization file host of one application (`civ_file_calls.rs` on its context).
struct CivFileHost(crate::screens::civ_file_calls::CivFileContext);

impl ee_sim::tech::civ_file::CivFileHost for CivFileHost {
    fn call(&mut self, op: u32, a: i64) -> ee_sim::tech::civ_file::EeTechCivFileReply {
        let mut reply = ee_sim::tech::civ_file::EeTechCivFileReply::default();
        if op == ee_sim::tech::civ_file::EE_TECH_CIVF_OP_STATE {
            let name_ptr = &self.0.name as *const _ as usize;
            reply.text = crate::gamecpp::wstr::bytes(name_ptr);
            reply.characters = crate::gamecpp::wstr::len(name_ptr) as u32;
            reply.upgrades = self.0.upgrades.clone();
            return reply;
        }
        let ctx = &mut self.0 as *mut crate::screens::civ_file_calls::CivFileContext as usize;
        let call = ee_sim::tech::civ_file::EeTechCivFileCall { op, a };
        crate::screens::civ_file_calls::host(&mut crate::screens::game_cpp::Ffi, ctx, &call, &mut reply);
        reply
    }
}

/// `EEApplyCivilizationFile(name, player)`: gives a player (the `EEPlayer*`) the civilization of a file (the
/// game's, else the user's), buying its upgrades at no cost; a game file's premade civilization keeps its localized
/// name (ee_sim tech civ_file.rs `apply_file`); then the capture's CVAF record (TEST ONLY). The load's result.
pub(crate) fn apply_civilization_file(name: &[u8], player: usize) -> i32 {
    let mut host = CivFileHost(crate::screens::civ_file_calls::CivFileContext {
        unused: 0,
        player,
        name: ee_base::ustring::EeUWideStringObj { rec: ee_base::ustring::ee_uwstring_new() },
        upgrades: Vec::new(),
        file: name.to_vec(),
    });
    let result = ee_sim::tech::civ_file::apply_file(&mut host, name) as i32;
    // SAFETY: the context's own string, not used again
    unsafe { host.0.name.free() };
    let ffi = &mut crate::screens::game_cpp::Ffi;
    crate::screens::civ_capture::apply_file(ffi, name, player, result, &mut ee_sim::app::capture::commit);
    result
}

/// `EEApplyCivilizationFile(name, player)` for the C++ callers (`name` NUL-terminated, `player` the `EEPlayer*`).
pub unsafe fn ee_screens_civ_apply_file(name: *const core::ffi::c_char, player: *mut c_void) -> i32 {
    // SAFETY: the caller's string
    let name = if name.is_null() { &[][..] } else { unsafe { core::ffi::CStr::from_ptr(name) }.to_bytes() };
    apply_civilization_file(name, player as usize)
}

/// `EEAEManager::CollectEffects(radius, location, player, list, unit)` (`list` the `EEUnitAreaEffectList*`, `unit`
/// the `EEComplexUnit*`; `area_effect_manager.rs`).
pub fn ee_screens_aem_collect(radius: f32, x: f32, y: f32, player: u32, list: *mut c_void, unit: *mut c_void) {
    let ffi = &mut crate::screens::game_cpp::Ffi;
    crate::screens::area_effect_manager::collect_effects(ffi, radius, x, y, player as u64, list as usize, unit as usize)
}

/// `gAEManager.HasAreaEffect(kind, x, y, player)`: an effect of the kind covers the tile and affects the player (the
/// computer player's centres, ee_sim cp player_world.rs).
pub fn ee_screens_aem_has_area_effect(kind: i32, x: i32, y: i32, player: i32) -> bool {
    let m = crate::screens::ae_direct::aem_manager() as *mut c_void;
    !ee_screens_aem_find(m, kind, x as f32, y as f32, player as u32, false, core::ptr::null_mut()).is_null()
}

/// `gAEManager.mTemplates.mItems[index]->mRadius` (ee_sim cp player_world.rs).
pub fn ee_screens_aem_template_radius(index: u32) -> f32 {
    crate::screens::civ_direct::aem_template_radius(index as usize)
}

/// `EEAEManager::FindEffect(kind, x, y, player, mode, exclude)` on the manager -> the `EEAreaEffect*` or NULL.
pub fn ee_screens_aem_find(
    manager: *mut c_void,
    kind: i32,
    x: f32,
    y: f32,
    player: u32,
    mode: bool,
    exclude: *mut c_void,
) -> *mut c_void {
    let ffi = &mut crate::screens::game_cpp::Ffi;
    let m = manager as usize;
    crate::screens::area_effect_manager::find_effect(ffi, m, kind as i64, x, y, player as u64, mode, exclude as usize)
        as *mut c_void
}

/// The area effects' running state's I/O over an `FSFile` (was EEAEManager.cpp's `EEAEIoCall`).
struct AesFileIo(crate::gamecpp::persistent::Pf);

impl ee_sim::tech::calamity_record::CalamityIo for AesFileIo {
    fn read_ulong(&mut self, out: &mut u32) -> i32 {
        self.0.read_ulong(out) as i32
    }
    fn read_long(&mut self, out: &mut i32) -> i32 {
        self.0.read_long(out) as i32
    }
    fn read_f32(&mut self, out: &mut f32) -> i32 {
        self.0.read_f32(out) as i32
    }
    fn read_bool(&mut self, out: &mut bool) -> i32 {
        self.0.read_bool(out) as i32
    }
    fn write_ulong(&mut self, value: u32) -> i32 {
        self.0.write_ulong(value) as i32
    }
    fn write_long(&mut self, value: i32) -> i32 {
        self.0.write_long(value) as i32
    }
    fn write_f32(&mut self, value: f32) -> i32 {
        self.0.write_f32(value) as i32
    }
    fn write_bool(&mut self, value: bool) -> i32 {
        self.0.write_bool(value) as i32
    }
}

/// `EEAEManager::Load(file)` on the manager -> its result (`area_effect_running.rs`).
pub fn ee_screens_aes_load_templates(manager: *mut c_void, file: *mut c_void) -> i32 {
    let ffi = &mut crate::screens::game_cpp::Ffi;
    crate::screens::area_effect_running::load_templates(ffi, manager as usize, file as usize)
}

/// `EEAESaveRunningState`: written to the `FSFile` `file`.
pub fn ee_screens_aes_save(file: *mut c_void) {
    let mut io = AesFileIo(crate::gamecpp::persistent::Pf(file as usize));
    crate::screens::area_effect_running::save(&mut crate::screens::game_cpp::Ffi, &mut io)
}

/// `EEAELoadRunningState`: read from the `FSFile` `file` -> the read's result.
pub fn ee_screens_aes_load(file: *mut c_void) -> i32 {
    let mut io = AesFileIo(crate::gamecpp::persistent::Pf(file as usize));
    crate::screens::area_effect_running::load(&mut crate::screens::game_cpp::Ffi, &mut io)
}

/// `EEUnitAreaEffectList::ApplyModifiers(kind, value, out, unit)` on the list (`value` and `out` the caller's longs).
pub fn ee_screens_ael_apply_modifiers(
    list: *mut c_void,
    kind: i32,
    value: *const i32,
    out: *mut i32,
    unit: *mut c_void,
) {
    let ffi = &mut crate::screens::game_cpp::Ffi;
    let (l, v, o) = (list as usize, value as usize, out as usize);
    crate::screens::area_effect_lists::apply_modifiers(ffi, l, kind as i64, v, o, unit as usize)
}

/// `EEUnitAreaEffectList::Remove(kind)` on the list -> whether one was removed.
pub fn ee_screens_ael_remove(list: *mut c_void, kind: i32) -> bool {
    crate::screens::area_effect_lists::remove(&mut crate::screens::game_cpp::Ffi, list as usize, kind as i64)
}

/// `EEUnitAreaEffectList::MarkDirty` on the list.
pub fn ee_screens_ael_mark_dirty(list: *mut c_void) {
    crate::screens::area_effect_lists::mark_dirty(&mut crate::screens::game_cpp::Ffi, list as usize)
}

unsafe fn bytes<'a>(text: *const u8, length: usize) -> &'a [u8] {
    if text.is_null() || length == 0 {
        &[]
    } else {
        unsafe { core::slice::from_raw_parts(text, length) }
    }
}

// ---- the builder's entry points

/// `CivBuilderEditCivilization`.
pub fn ee_screens_cb_edit_civilization() -> i32 {
    civ_whole::edit_civilization(&mut Host)
}

/// `CivBuilderCreateCivilization(civ, reload)` (`civ` an `EECivilization*`).
pub fn ee_screens_cb_create_civilization(civ: usize, reload: bool) -> i32 {
    civ_whole::create_civilization(&mut Host, civ, reload)
}

/// `EEProcessTimerExpired`.
pub fn ee_screens_cb_timer_expired() -> i32 {
    civ_whole::process_timer_expired(&mut Host)
}

/// `EESetCivBuilderButtonBlinking`.
pub fn ee_screens_cb_set_blinking(blinking: bool) -> i32 {
    civ_whole::set_blinking(&mut Host, blinking)
}

/// `CivBuilderSaveCivilization(name, overwrite)` (UTF-8 bytes).
pub unsafe fn ee_screens_cb_save_civilization(name: *const u8, length: usize, overwrite: bool) -> i32 {
    civ_whole::save_civilization(&mut Host, unsafe { bytes(name, length) }, overwrite)
}

/// `CivBuilderEditCurrentCivilization`: the current player's civilization edited.
pub fn ee_screens_cb_edit_current() {
    civ_whole::edit_current_civilization(&mut Host)
}

/// The edited civilization deleted (`delete gEditableCivilization`).
pub fn ee_screens_cb_free_civilization() {
    civ_whole::free_editable()
}

/// A question's Yes (`EE_SCREENS_CBW_ANSWER_*`) with its form.
pub fn ee_screens_cb_answer(which: i64, form: *mut c_void) {
    civ_whole::answer(&mut Host, which, form as usize)
}

/// TEST ONLY (the builder's gate, `EESimCivBuilder.cpp`): the edited civilization: 0 its kind (0 none, 1 an edit,
/// 2 a creator, 3 an unlimited creator), 1 its points left, 2 its maximum, 3 `mPointsLeft`, 4 its player, 5 whether
/// it has choices, 6 whether it can change, 7 its picked upgrades' count, 8 picked upgrade `index`, 9 its upgrade ids'
/// count, 10 id `index`.
pub fn ee_screens_cb_civilization_query(what: u32, index: u32) -> i64 {
    let Some(e) = civ_whole::editable() else { return 0 };
    let h = &mut Host;
    match what {
        0 => match e.creator {
            None => 1,
            Some(false) => 2,
            Some(true) => 3,
        },
        1 => e.points_left() as i64,
        2 => e.max_points(h),
        3 => e.points.get() as i64,
        4 => e.player as i64,
        5 => e.has_choices(h) as i64,
        6 => e.can_change(h) as i64,
        7 => e.upgrades.borrow().len() as i64,
        8 => e.upgrades.borrow().get(index as usize).copied().unwrap_or(0) as i64,
        9 => e.copy_upgrade_ids(h).len() as i64,
        10 => e.copy_upgrade_ids(h).get(index as usize).copied().unwrap_or(0) as i64,
        _ => 0,
    }
}

/// TEST ONLY: the edited civilization's name into `out` (`capacity` bytes) -> its length.
pub unsafe fn ee_screens_cb_civilization_name(out: *mut u8, capacity: usize) -> usize {
    let name = civ_whole::editable().map(|e| e.name()).unwrap_or_default();
    if !out.is_null() {
        let n = name.len().min(capacity);
        unsafe { core::ptr::copy_nonoverlapping(name.as_ptr(), out, n) };
    }
    name.len()
}

/// TEST ONLY: the last saved civilization file's name (`gLastCivilizationFile`) into `out` -> its length.
pub unsafe fn ee_screens_cb_last_file(out: *mut u8, capacity: usize) -> usize {
    let name = civ_whole::state().last_file;
    if !out.is_null() {
        let n = name.len().min(capacity);
        unsafe { core::ptr::copy_nonoverlapping(name.as_ptr(), out, n) };
    }
    name.len()
}

#[cfg(test)]
mod civ_file_reply_tests {
    use super::*;
    use ee_sim::tech::civ_file::CivFileHost as _;

    /// The file's state as the application reads it (EE_TECH_CIVF_OP_STATE): the context's name (its bytes and
    /// characters) and its upgrades, owned in the reply.
    #[test]
    fn the_state_hands_the_contexts_name_and_upgrades() {
        let mut host = CivFileHost(crate::screens::civ_file_calls::CivFileContext {
            unused: 0,
            player: 0,
            name: ee_base::ustring::EeUWideStringObj::from_bytes(b"Rome"),
            upgrades: vec![0x20003, 0x30001],
            file: b"Rome.civ".to_vec(),
        });
        let r = host.call(ee_sim::tech::civ_file::EE_TECH_CIVF_OP_STATE, 0);
        assert_eq!((r.text.as_slice(), r.characters), (&b"Rome"[..], 4));
        assert_eq!(r.upgrades, [0x20003, 0x30001]);
    }
}
