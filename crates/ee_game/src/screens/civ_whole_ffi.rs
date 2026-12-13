//! Entry points for the civilization builder, file application, and area effects.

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
            Some(FormOp::PushChoice) => {
                crate::screens::civ_choice_ffi::push();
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
    crate::screens::startup_files::directory(b"Users\\default\\Civilizations\\")
}

/// `UIFileListBox::CreateEntries(1)` on the dialog `form`'s file list: the civilization files listed, sorted.
fn fill_file_list(form: i64) {
    let names = crate::screens::startup_files::file_names(&civilizations_directory());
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
    if !crate::screens::startup_files::native(&path).is_some_and(|p| std::fs::remove_file(p).is_ok()) {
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
        let call = ee_sim::tech::civ_file::EeTechCivFileCall { op, a };
        crate::screens::civ_file_calls::host(&mut crate::screens::game_cpp::Ffi, &mut self.0, &call, &mut reply);
        reply
    }
}

/// `EEApplyCivilizationFile(name, player)`: gives a player (the `EEPlayer*`) the civilization of a file (the
/// game's, else the user's), buying its upgrades at no cost; a game file's premade civilization keeps its localized
/// name (ee_sim tech civ_file.rs `apply_file`); then the capture's CVAF record (TEST ONLY). The load's result.
pub(crate) fn apply_civilization_file(name: &[u8], player: usize) -> i32 {
    let mut host = CivFileHost(crate::screens::civ_file_calls::CivFileContext::new(player, name));
    let result = ee_sim::tech::civ_file::apply_file(&mut host, name) as i32;
    drop(host);
    let ffi = &mut crate::screens::game_cpp::Ffi;
    crate::screens::civ_capture::apply_file(ffi, name, player, result, &mut ee_sim::app::capture::commit);
    result
}

/// Copy the player's file name before loading can change its civilization.
pub(crate) fn apply_player_civilization(player: usize) {
    if player == 0 {
        return;
    }
    let names = ee_sim::units::player_objects::names_of(player as u64);
    let name = crate::gamecpp::records::ref_of(names).mCivilizationFile.bytes_vec();
    apply_civilization_file(&name, player);
}

use super::area_effect_lists::EffectList;
use ee_sim::ids::{AreaEffectHandle, AreaOwnerHandle};
use ee_sim::tech::area_effect::UnitEffectList;

/// Resolve the generated list on each access so callbacks may move units.
pub fn ee_screens_aem_collect(radius: f32, x: f32, y: f32, player: u32, unit: usize) {
    crate::screens::area_effect_manager::collect_effects(
        &mut crate::screens::game_cpp::Ffi,
        radius,
        x,
        y,
        player as u64,
        unit,
    )
}

pub fn ee_screens_aem_has_area_effect(kind: i32, x: i32, y: i32, player: i32) -> bool {
    ee_screens_aem_find(kind, x as f32, y as f32, player as u32, false, None).is_some()
}

pub fn ee_screens_aem_template_radius(index: u32) -> f32 {
    crate::screens::civ_direct::aem_template_radius(index as usize)
}

/// Skip the excluded unit's generated effects, when supplied.
pub fn ee_screens_aem_find(
    kind: i32,
    x: f32,
    y: f32,
    player: u32,
    mode: bool,
    exclude: Option<AreaOwnerHandle>,
) -> Option<AreaEffectHandle> {
    let ffi = &mut crate::screens::game_cpp::Ffi;
    AreaEffectHandle::from_raw(crate::screens::area_effect_manager::find_effect(
        ffi,
        crate::screens::ae_direct::aem_manager(),
        kind as i64,
        x,
        y,
        player as u64,
        mode,
        exclude,
    ))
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
    crate::screens::area_effect_running::load(&mut io, |state| {
        crate::physics::after_load_rust(Box::new(move || {
            crate::screens::area_effect_running::restore(&mut crate::screens::game_cpp::Ffi, &state);
        }));
    })
}

/// Apply each matching effect to the supplied value and return the last result.
pub fn ee_screens_ael_apply_modifiers(unit: usize, kind: i32, value: i32) -> i32 {
    crate::screens::area_effect_lists::apply_modifiers(
        &mut crate::screens::game_cpp::Ffi,
        EffectList(unit, UnitEffectList::Affecting),
        kind,
        value,
        unit,
    )
}

pub fn ee_screens_ael_remove(unit: usize, kind: i32) -> bool {
    crate::screens::area_effect_lists::remove(
        &mut crate::screens::game_cpp::Ffi,
        EffectList(unit, UnitEffectList::Generated),
        kind as i64,
    )
}

pub fn ee_screens_ael_mark_dirty(unit: usize) {
    crate::screens::area_effect_lists::mark_dirty(
        &mut crate::screens::game_cpp::Ffi,
        EffectList(unit, UnitEffectList::Generated),
    )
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
pub fn ee_screens_cb_save_civilization(name: &[u8], overwrite: bool) -> i32 {
    civ_whole::save_civilization(&mut Host, name, overwrite)
}

/// `CivBuilderEditCurrentCivilization`: the current player's civilization edited.
pub fn ee_screens_cb_edit_current() {
    civ_whole::edit_current_civilization(&mut Host)
}

/// A question's Yes (`EE_SCREENS_CBW_ANSWER_*`) with its form.
pub fn ee_screens_cb_answer(which: i64, form: usize) {
    civ_whole::answer(&mut Host, which, form)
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
        3 => e.choices().points as i64,
        4 => e.player as i64,
        5 => e.has_choices(h) as i64,
        6 => e.can_change(h) as i64,
        7 => e.choices().upgrades.len() as i64,
        8 => e.choices().upgrades.get(index as usize).copied().unwrap_or(0) as i64,
        9 => e.copy_upgrade_ids(h).len() as i64,
        10 => e.copy_upgrade_ids(h).get(index as usize).copied().unwrap_or(0) as i64,
        _ => 0,
    }
}

/// Copy the available prefix and return the full length for sizing queries.
fn copy_name(name: &[u8], out: &mut [u8]) -> usize {
    let n = name.len().min(out.len());
    out[..n].copy_from_slice(&name[..n]);
    name.len()
}

pub fn ee_screens_cb_civilization_name(out: &mut [u8]) -> usize {
    let name = civ_whole::editable().map(|e| e.name()).unwrap_or_default();
    copy_name(&name, out)
}

pub fn ee_screens_cb_last_file(out: &mut [u8]) -> usize {
    copy_name(&civ_whole::state().last_file, out)
}
