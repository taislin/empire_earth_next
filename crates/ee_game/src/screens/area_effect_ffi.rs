//! Simulation callbacks for area effects. Lists are selected by unit and kind.
//! Each entry is a retained handle into the effect store.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use std::sync::atomic::AtomicBool;

use super::area_effect_lists::EffectList;
use ee_sim::ids::AreaEffectHandle;
use ee_sim::tech::area_effect::{is_immunity, UnitEffectList};

use crate::screens::ae_direct;
use crate::screens::area_effect_obj as obj;
use crate::screens::game_cpp::{Cpp, Ffi};

pub fn ee_screens_ae_dereference(effect: Option<AreaEffectHandle>) {
    if let Some(effect) = effect {
        ae_direct::effect_dereference(effect.raw());
    }
}

pub fn ee_screens_ael_add(unit: usize, effect: AreaEffectHandle) {
    ae_direct::ael_add(EffectList(unit, UnitEffectList::Generated), effect)
}

pub fn ee_screens_ael_clear(unit: usize, kind: UnitEffectList) {
    ae_direct::clear(EffectList(unit, kind))
}

pub fn ee_screens_ae_checksum(effect: AreaEffectHandle) -> i32 {
    crate::screens::civ_direct::aec_checksum(effect.raw()) as i32
}

/// Copy the fields before resolving the owner, which queries the world.
pub fn ee_screens_ae_dump(effect: AreaEffectHandle) -> String {
    let fields = obj::fields(effect.raw());
    let owner = fields.mUnit.map(|owner| crate::screens::civ_direct::aes_unit_id(owner.raw()) as u32);
    obj::dump_text(&fields, owner)
}

/// `AppliedTo(unit)` (the shim list's `aem_applied_to`).
pub fn ee_screens_ae_applied_to(effect: usize, unit: usize) {
    obj::applied(&mut Ffi, effect, unit, false)
}

pub fn ee_screens_ae_removed_from(effect: usize, unit: usize) {
    obj::applied(&mut Ffi, effect, unit, true)
}

/// `Covers(player, unit, point)` (`aem_covers`).
pub fn ee_screens_ae_covers(effect: usize, player: u64, unit: usize, x: f32, y: f32) -> bool {
    obj::covers(&mut Ffi, effect, player, unit, x, y)
}

/// `GetStrength` (`ael_strength`).
pub fn ee_screens_ae_strength(effect: usize) -> i64 {
    obj::strength(&mut Ffi, effect) as i64
}

pub fn ee_screens_ae_level(effect: usize) -> i64 {
    obj::level(&mut Ffi, effect) as i64
}

pub fn ae_kind(effect: usize) -> i32 {
    obj::kind(effect)
}

pub fn ae_max_level(effect: usize) -> i32 {
    obj::max_level(&mut Ffi, effect)
}

pub fn ee_screens_ae_radius(effect: usize) -> f32 {
    obj::radius(&mut Ffi, effect)
}

/// `IsImmunity` (`aem_is_immunity`).
pub fn ee_screens_ae_is_immunity(effect: usize) -> bool {
    is_immunity(&obj::fields(effect))
}

/// Write the result only when the effect applies.
pub fn ee_screens_ae_modify(effect: usize, kind: i32, value: i32, out: &mut i32) -> bool {
    match obj::modify(&mut Ffi, effect, kind, value) {
        Some(m) => {
            *out = m;
            true
        }
        None => false,
    }
}

/// `MarkDirty` (`ael_mark_dirty`).
pub fn ee_screens_ae_mark_dirty(effect: usize) {
    obj::mark_dirty(effect)
}

/// `Recount(arg)` (`ael_recount`; the argument unread).
pub fn ee_screens_ae_recount(effect: usize, _value: f32) {
    obj::recount(&mut Ffi, effect)
}

/// `Tick(unit, elapsed)` (`ael_tick`).
pub fn ee_screens_ae_tick(effect: usize, unit: usize, elapsed: f32) {
    obj::tick(&mut Ffi, effect, unit, elapsed)
}

/// `ShowOn(unit)` (`ael_show_on`).
pub fn ee_screens_ae_show_on(effect: usize, unit: usize) {
    obj::show_on(&mut Ffi, effect, unit)
}

/// `IsInRange(point)` (`aem_in_range`).
pub fn ee_screens_ae_in_range(effect: usize, x: f32, y: f32) -> bool {
    obj::in_range(&mut Ffi, effect, x, y)
}

/// The effect's template's `AffectsPlayer(player, (long)(unsigned long)other)` (`aem_affects_player`).
pub fn ee_screens_ae_affects_player(effect: usize, player: i64, other: u64) -> bool {
    let t = Ffi.ae_template(effect);
    obj::template_affects(&mut Ffi, t, player as i32, other as u32 as i32 as i32, false)
}

/// The same reversed (`aem_affects_player_reversed`).
pub fn ee_screens_ae_affects_player_reversed(effect: usize, player: i64, other: u64) -> bool {
    let t = Ffi.ae_template(effect);
    obj::template_affects(&mut Ffi, t, player as i32, other as u32 as i32 as i32, true)
}

pub fn ee_screens_aem_tick(manager: usize, elapsed: f32) {
    obj::manager_tick(&mut Ffi, manager, elapsed)
}

pub fn ee_screens_aem_clear(manager: usize) {
    obj::manager_clear(&mut Ffi, manager)
}

pub fn ee_screens_aem_clear_effects(manager: usize) {
    obj::clear_effects(&mut Ffi, manager)
}

pub fn ee_screens_aem_create(manager: usize, index: u64, unit: usize) -> usize {
    obj::create(&mut Ffi, manager, index, unit)
}

/// `LoadTemplateMedia(index)` / `UnloadTemplateMedia(index)` (`load` false).
pub fn ee_screens_aem_template_media(manager: usize, index: u64, load: bool) {
    obj::template_media(&mut Ffi, manager, index, load)
}

/// `EEUnitAreaEffectList::KeepStrongest`.
pub fn ee_screens_ael_keep_strongest(unit: usize) {
    crate::screens::area_effect_lists::keep_strongest(&mut Ffi, EffectList(unit, UnitEffectList::Affecting))
}

/// TEST ONLY: the capture's record after a tick (`EEAECaptureTick`'s target).
pub fn ee_screens_ae_capture_tick(elapsed: f32) {
    static TEMPLATES: AtomicBool = AtomicBool::new(false);
    crate::screens::area_effect_capture::tick(&mut Ffi, elapsed, &TEMPLATES, &mut ee_sim::app::capture::commit)
}
